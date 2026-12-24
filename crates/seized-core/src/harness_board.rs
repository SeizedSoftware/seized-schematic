//! The nailboard environment (T10.61; spec HDOC-002, HDOC-004, HDOC-037, HDOC-041,
//! HDOC-050): the General info a nailboard's headers read; the tree of its page, one row per
//! source object, with the hide, selectable and permanent highlight states of its elements;
//! Hide all but selected and Remove all permanent highlights; Go to source; and the states
//! an Update keeps.
//!
//! A nailboard's page holds the drawing (ADR-0158); its document holds the General info.
//! A page property a nailboard's page lacks is read from its document, so a header field or
//! special text naming the revision shows the document's.

use std::collections::{BTreeMap, BTreeSet};

use crate::command::Change;
use crate::harness_doc as hd;
use crate::harness_nailboard as nb;
use crate::harness_project as hpj;
use crate::object::{Document, Object, ObjectId};
use crate::value::Value;

/// A 2D document's informational scale (HDOC-002): text, never the page's drawing scale,
/// which stays 1:1.
pub const SCALE_KEY: &str = "harness_document.scale";
/// The element states a nailboard's elements carry, as the 3D document's objects do.
pub const STATES: [&str; 3] = [hd::HIDDEN_KEY, hd::UNSELECTABLE_KEY, hd::HIGHLIGHTED_KEY];

/// The harness 2D document owning page `page`, if any.
pub fn document_of_page(doc: &Document, page: ObjectId) -> Option<&Object> {
    let key = page.0.to_string();
    doc.of_class(hpj::DOCUMENT_CLASS)
        .find(|d| d.text(nb::PAGE_KEY) == key)
}

/// Page property `key` of `page`: its own, else, on a nailboard's page, its document's
/// (HDOC-002: the General info is available to headers).
pub fn page_value<'d>(doc: &'d Document, page: &'d Object, key: &str) -> Option<&'d Value> {
    page.get(key)
        .or_else(|| document_of_page(doc, page.id)?.get(key))
}

/// The source object element `e` was generated from; none for the user's own drawing.
pub fn source_of(e: &Object) -> Option<ObjectId> {
    ObjectId::parse(e.text(nb::OF_KEY))
}

/// One row of the tree (HDOC-004): a source object and its elements, or the user's own
/// elements one by one.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    /// The source object; the nailboard itself for its pins; none for a user element.
    pub source: Option<ObjectId>,
    pub label: String,
    pub elements: Vec<ObjectId>,
}

/// The tree's groups (HDOC-004), sorted by type and then by name.
#[derive(Debug, Clone, PartialEq)]
pub struct Group {
    pub label: &'static str,
    pub rows: Vec<Row>,
}

/// The tree of nailboard `board`'s page.
pub fn tree(doc: &Document, board: &Object) -> Vec<Group> {
    let Some(page) = ObjectId::parse(board.text(nb::PAGE_KEY)) else {
        return Vec::new();
    };
    let mut by_source: BTreeMap<ObjectId, Vec<ObjectId>> = BTreeMap::new();
    let mut own = Vec::new();
    for e in crate::graphics::elements(doc, page) {
        match source_of(e) {
            Some(s) => by_source.entry(s).or_default().push(e.id),
            None => own.push(e),
        }
    }
    let whole = nodes(doc, board, page);
    let mut groups: BTreeMap<(u8, &'static str), Vec<Row>> = BTreeMap::new();
    for (s, elements) in by_source {
        let (order, label, name) = if s == board.id {
            (0, "Pins", String::new())
        } else {
            match doc.get(s) {
                Some(o) if o.class == hd::PLACEMENT_CLASS || o.class == hd::PATH_CLASS => {
                    let c = hd::category(o);
                    (1 + c as u8, c.label(), o.text(hd::NAME_KEY).to_string())
                }
                Some(o) if o.class == crate::harness_paths::CONTROL_POINT_CLASS => {
                    (100, "Control points", String::new())
                }
                Some(o) if o.class == crate::harness_board_raster::CLASS => {
                    (97, "Raster", String::new())
                }
                Some(o) if o.class == crate::harness_board_sheet::CLASS => {
                    let part = o.text(hd::PART_KEY).to_string();
                    (94, "Borders and headers", part)
                }
                Some(o) if o.class == crate::harness_board_print::CLASS => {
                    let f = crate::harness_board_print::PrintFrame::of(o);
                    (103, "Print frames", f.name)
                }
                Some(o) if o.class == crate::harness_board_dims::SPIDER_CLASS => {
                    (98, "Spider diagrams", String::new())
                }
                Some(o) if o.class == crate::harness_drawing_layout::USER_POINT_CLASS => {
                    (100, "Control points", o.text(hd::NAME_KEY).to_string())
                }
                Some(o) if o.class == crate::harness_board_annotations::CLASS => {
                    let a = crate::harness_board_annotations::Annotation::of(o);
                    (96, "Annotations", a.text)
                }
                Some(o) if o.class == crate::harness_board_fans::CLASS => {
                    (99, "Fan points", o.text(hd::NAME_KEY).to_string())
                }
                // A source gone since the last Update: its elements are still there.
                _ => (101, "Other", String::new()),
            }
        };
        groups.entry((order, label)).or_default().push(Row {
            source: Some(s),
            label: name,
            elements,
        });
    }
    // The user's own: what is bound to a point belongs to that point's harness (HDOC-040).
    let name = |id: ObjectId| {
        doc.get(id)
            .map(|o| o.text(hd::NAME_KEY))
            .unwrap_or_default()
    };
    let label = |e: &Object| match e.text(hd::NAME_KEY) {
        "" => crate::graphics::kind_name(e).to_string(),
        n => n.to_string(),
    };
    // A symbol or an imported drawing is one row, whatever it is made of.
    let mut blocks: BTreeMap<ObjectId, (usize, &Object, Vec<ObjectId>)> = BTreeMap::new();
    let mut alone = Vec::new();
    for (k, e) in own.into_iter().enumerate() {
        let block = doc.get(crate::groups::unit_of(doc, e.id, true));
        match block.filter(|b| b.class == crate::props::class::BLOCK) {
            Some(b) => blocks
                .entry(b.id)
                .or_insert((k, e, Vec::new()))
                .2
                .push(e.id),
            None => alone.push((k, e, None, vec![e.id])),
        }
    }
    let blocks = blocks.into_iter().map(|(b, (k, e, all))| {
        let name = doc.get(b).map(|b| b.text(crate::groups::BLOCK_NAME_KEY));
        (k, e, name, all)
    });
    let mut own: Vec<_> = alone.into_iter().chain(blocks).collect();
    own.sort_by_key(|(k, ..)| *k);
    for (_, e, block, elements) in own {
        let label = |e: &Object| block.map_or_else(|| label(e), str::to_string);
        let harness = crate::harness_board_bound::bound_to(e).map(|s| {
            let at = doc.get(s.id());
            let path = at.filter(|o| o.class == crate::harness_paths::CONTROL_POINT_CLASS);
            path.and_then(|o| doc.get(o.parent?))
                .or(at)
                .and_then(|o| crate::harness_groups::harness_of(doc, o))
        });
        let (group, label) = match harness {
            Some(Some(h)) => ((95, "2D objects"), format!("{}: {}", name(h), label(e))),
            Some(None) => ((95, "2D objects"), label(e)),
            None if block.is_some() => ((93, "Free symbols"), label(e)),
            None => ((102, "Drawn objects"), label(e)),
        };
        groups.entry(group).or_default().push(Row {
            source: None,
            label,
            elements,
        });
    }
    let node = if nb::is_cable_drawing(board) {
        "Cable units"
    } else {
        "Wire harnesses"
    };
    (!whole.is_empty())
        .then_some(((0, node), whole))
        .into_iter()
        .chain(groups)
        .map(|((_, label), mut rows)| {
            rows.sort_by(|a, b| a.label.cmp(&b.label));
            Group { label, rows }
        })
        .collect()
}

/// The harnesses or cable units drawing `board` is of, each with all that is drawn of it
/// (HDOC-031): what is done to the row is done to the whole.
fn nodes(doc: &Document, board: &Object, page: ObjectId) -> Vec<Row> {
    let elements = crate::graphics::elements(doc, page);
    let row = |s: nb::Source| {
        let members: std::collections::BTreeSet<ObjectId> =
            nb::source_members(doc, &s).into_iter().collect();
        let holds = |o: ObjectId| {
            members.contains(&o)
                || doc
                    .get(o)
                    .filter(|o| o.class == crate::harness_paths::CONTROL_POINT_CLASS)
                    .and_then(|o| o.parent)
                    .is_some_and(|p| members.contains(&p))
        };
        let of: Vec<ObjectId> = elements
            .iter()
            .filter(|e| {
                source_of(e)
                    .or_else(|| crate::harness_board_bound::bound_to(e).map(|at| at.id()))
                    .is_some_and(holds)
            })
            .map(|e| e.id)
            .collect();
        (!of.is_empty()).then(|| Row {
            source: Some(s.harness),
            label: doc
                .get(s.harness)
                .map(|h| h.text(hd::NAME_KEY).to_string())
                .unwrap_or_default(),
            elements: of,
        })
    };
    nb::sources(board).into_iter().filter_map(row).collect()
}

/// The harness or cable unit of drawing `board` that `chosen` are all the elements of.
pub fn node_of(doc: &Document, board: &Object, chosen: &[ObjectId]) -> Option<nb::Source> {
    let page = ObjectId::parse(board.text(nb::PAGE_KEY))?;
    let chosen: std::collections::BTreeSet<ObjectId> = chosen.iter().copied().collect();
    let row = nodes(doc, board, page).into_iter().find(|r| {
        r.elements.len() == chosen.len() && r.elements.iter().all(|e| chosen.contains(e))
    })?;
    nb::sources(board)
        .into_iter()
        .find(|s| Some(s.harness) == row.source)
}

/// All that is drawn of `harness` on drawing `board`.
pub fn elements_of(doc: &Document, board: &Object, harness: ObjectId) -> Vec<ObjectId> {
    ObjectId::parse(board.text(nb::PAGE_KEY))
        .map(|page| nodes(doc, board, page))
        .unwrap_or_default()
        .into_iter()
        .find(|r| r.source == Some(harness))
        .map(|r| r.elements)
        .unwrap_or_default()
}

/// The classes of what stands on a drawing alone: deleted by deleting what shows it.
const OWN_CLASSES: [&str; 6] = [
    crate::harness_board_sheet::CLASS,
    crate::harness_board_raster::CLASS,
    crate::harness_board_print::CLASS,
    crate::harness_board_dims::SPIDER_CLASS,
    crate::harness_board_annotations::CLASS,
    crate::harness_board_fans::CLASS,
];

/// `id`, an object that stands on the drawing of `page` alone, gone with all that shows it.
pub fn remove_own(doc: &Document, page: ObjectId, id: ObjectId) -> Vec<Change> {
    crate::graphics::elements(doc, page)
        .into_iter()
        .filter(|e| source_of(e) == Some(id))
        .map(|e| Change::Remove(e.id))
        .chain([Change::Remove(id)])
        .collect()
}

/// What goes besides `elements` when they are deleted from `page`: the rasters, print frames,
/// spider diagrams, annotations and fan points they show, which Update would draw again.
pub fn removed_with(doc: &Document, page: ObjectId, elements: &[ObjectId]) -> Vec<ObjectId> {
    let own: BTreeSet<ObjectId> = elements
        .iter()
        .filter_map(|e| source_of(doc.get(*e)?))
        .filter(|s| {
            doc.get(*s)
                .is_some_and(|s| OWN_CLASSES.contains(&s.class.as_str()))
        })
        .collect();
    let shown = crate::graphics::elements(doc, page)
        .into_iter()
        .filter(|e| source_of(e).is_some_and(|s| own.contains(&s)))
        .map(|e| e.id);
    let mut out: BTreeSet<ObjectId> = own.iter().copied().chain(shown).collect();
    out.retain(|x| !elements.contains(x));
    out.into_iter().collect()
}

/// Whether every one of `elements` has state `key`.
pub fn all(doc: &Document, elements: &[ObjectId], key: &str) -> bool {
    !elements.is_empty()
        && elements
            .iter()
            .filter_map(|e| doc.get(*e))
            .all(|e| e.get(key).and_then(Value::as_bool) == Some(true))
}

/// The changes giving `elements` state `key` `on` (HDOC-004 quick actions, HDOC-037).
pub fn set_state(doc: &Document, elements: &[ObjectId], key: &str, on: bool) -> Vec<Change> {
    elements
        .iter()
        .filter_map(|e| doc.get(*e))
        .filter(|e| (e.get(key).and_then(Value::as_bool) == Some(true)) != on)
        .map(|e| Change::set(e.id, key, Value::Bool(on)))
        .collect()
}

/// Hide all but selected (HDOC-037): every other element of page `page` hidden.
pub fn hide_all_but(doc: &Document, page: ObjectId, keep: &BTreeSet<ObjectId>) -> Vec<Change> {
    let others: Vec<ObjectId> = crate::graphics::elements(doc, page)
        .into_iter()
        .map(|e| e.id)
        .filter(|e| !keep.contains(e))
        .collect();
    set_state(doc, &others, hd::HIDDEN_KEY, true)
}

/// Show all, or Remove all permanent highlights (HDOC-037), on page `page`.
pub fn clear_state(doc: &Document, page: ObjectId, key: &str) -> Vec<Change> {
    let all: Vec<ObjectId> = crate::graphics::elements(doc, page)
        .into_iter()
        .map(|e| e.id)
        .collect();
    set_state(doc, &all, key, false)
}

/// Go to source (HDOC-041): the 3D document holding source object `s`, and the object to
/// select there (a control point's path).
pub fn source_target(doc: &Document, s: ObjectId) -> Option<(ObjectId, ObjectId)> {
    let mut o = doc.get(s)?;
    if o.class == crate::harness_paths::CONTROL_POINT_CLASS {
        o = doc.get(o.parent?)?;
    }
    let d = doc.get(o.parent?)?;
    (d.class == hpj::DOCUMENT_CLASS && hpj::kind(d).is_some_and(|k| k.is_3d()))
        .then_some((d.id, o.id))
}

/// The states of the elements of each source on page `page` (HDOC-050: an Update keeps
/// them): a state is kept for a source when every one of its elements had it, and with it
/// the colour of its highlight and the free properties given to it on the drawing.
pub fn kept_states(
    doc: &Document,
    page: ObjectId,
) -> BTreeMap<ObjectId, Vec<(&'static str, Value)>> {
    let mut by_source: BTreeMap<ObjectId, Vec<ObjectId>> = BTreeMap::new();
    for e in crate::graphics::elements(doc, page) {
        if let Some(s) = source_of(e) {
            by_source.entry(s).or_default().push(e.id);
        }
    }
    by_source
        .into_iter()
        .filter_map(|(s, es)| {
            let mut on: Vec<(&'static str, Value)> = STATES
                .into_iter()
                .filter(|k| all(doc, &es, k))
                .map(|k| (k, Value::Bool(true)))
                .collect();
            for key in [crate::harness_visibility::COLOR_KEY, hpj::FREE_KEY] {
                if let Some(v) = es.iter().find_map(|e| doc.get(*e)?.get(key).cloned()) {
                    on.push((key, v));
                }
            }
            (!on.is_empty()).then_some((s, on))
        })
        .collect()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::command::apply_raw;
    use crate::harness_nailboard::tests::{document, workspace};
    use crate::harness_project::DocKind;
    use crate::text::Special;
    use seized_geom::{Point, Shape};

    /// A nailboard of workspace harness WH1 with its page, updated once.
    pub(crate) fn board() -> (Document, ObjectId, ObjectId, ObjectId, ObjectId) {
        let mut doc = Document::new();
        let root = Object::new(crate::props::class::PROJECT);
        let rid = root.id;
        doc.insert(root);
        let (ws, h, b) = workspace(&mut doc);
        let n = document(&mut doc, DocKind::Nailboard);
        let mut page = Object::new(crate::props::class::PAGE);
        page.parent = Some(rid);
        let pid = page.id;
        doc.insert(page);
        let c = nb::set_sources(
            &doc,
            doc.get(n).unwrap(),
            &[nb::Source {
                document: ws,
                harness: h,
            }],
        )
        .unwrap();
        apply_raw(
            &mut doc,
            vec![
                c,
                Change::set(n, nb::PAGE_KEY, Value::Text(pid.0.to_string())),
            ],
        );
        update(&mut doc, n);
        (doc, n, pid, ws, b)
    }

    fn update(doc: &mut Document, n: ObjectId) {
        let settings =
            crate::settings::Settings::new(crate::settings::SettingsRegistry::standard());
        let cs = nb::update(doc, doc.get(n).unwrap(), &settings, 0).unwrap();
        apply_raw(doc, cs);
    }

    fn row_of(doc: &Document, n: ObjectId, s: ObjectId) -> Row {
        tree(doc, doc.get(n).unwrap())
            .into_iter()
            .flat_map(|g| g.rows)
            .find(|r| r.source == Some(s))
            .unwrap()
    }

    #[test]
    fn a_revision_entered_in_the_general_info_shows_in_a_header_text() {
        // T10.61 AC: a Revision value appears in a placed header.
        let (mut doc, n, page, _, _) = board();
        apply_raw(
            &mut doc,
            vec![Change::set(n, hd::REVISION_KEY, Value::Text("B".into()))],
        );
        let (_, c) = crate::text::new_text(
            page,
            Point::new(10.0, 10.0),
            [(
                crate::text::SPECIAL_KEY,
                Value::Text(Special::Page(hd::REVISION_KEY.into()).encode()),
            )],
        );
        let Change::Insert(t) = c else { unreachable!() };
        let settings =
            crate::settings::Settings::new(crate::settings::SettingsRegistry::standard());
        let fmt =
            crate::value::DisplayFormat::from_settings(&settings, crate::value::Lang::new("en"));
        let root = doc
            .of_class(crate::props::class::PROJECT)
            .next()
            .unwrap()
            .id;
        let shown = Special::of(&t).unwrap().content(
            &doc,
            &t,
            root,
            &fmt,
            &crate::device_tag::Completion::default(),
        );
        assert_eq!(shown, "B");
        // The page's own value wins.
        let p = doc.get(page).unwrap();
        assert_eq!(
            page_value(&doc, p, hd::REVISION_KEY).and_then(Value::as_text),
            Some("B")
        );
    }

    #[test]
    fn states_survive_an_update_and_the_users_own_drawing_stays() {
        // T10.61 AC: after a source change, Update refreshes and keeps user hatches; a hidden
        // source stays hidden.
        let (mut doc, n, page, ws, b) = board();
        let r = row_of(&doc, n, b);
        assert!(r.elements.len() >= 2, "{r:?}");
        let cs = set_state(&doc, &r.elements, hd::HIDDEN_KEY, true);
        apply_raw(&mut doc, cs);
        assert!(all(&doc, &row_of(&doc, n, b).elements, hd::HIDDEN_KEY));
        let (hatch, c) = crate::graphics::new_element(
            page,
            Shape::Circle {
                center: Point::new(0.0, 0.0),
                radius: 5.0,
            },
        );
        apply_raw(&mut doc, vec![c]);
        update(&mut doc, n);
        let after = row_of(&doc, n, b);
        assert!(
            after.elements.iter().all(|e| !r.elements.contains(e)),
            "regenerated"
        );
        assert!(all(&doc, &after.elements, hd::HIDDEN_KEY));
        assert!(doc.get(hatch).is_some());
        let groups = tree(&doc, doc.get(n).unwrap());
        assert!(groups.iter().any(|g| g.label == "Drawn objects"));
        // Hide all but the hatch; show all; highlight and remove all highlights.
        let keep: BTreeSet<ObjectId> = [hatch].into_iter().collect();
        let cs = hide_all_but(&doc, page, &keep);
        apply_raw(&mut doc, cs);
        assert!(!hd::hidden(doc.get(hatch).unwrap()));
        assert!(all(&doc, &after.elements, hd::HIDDEN_KEY));
        let cs = clear_state(&doc, page, hd::HIDDEN_KEY);
        apply_raw(&mut doc, cs);
        assert!(
            !after
                .elements
                .iter()
                .any(|e| hd::hidden(doc.get(*e).unwrap()))
        );
        let cs = set_state(&doc, &after.elements, hd::HIGHLIGHTED_KEY, true);
        apply_raw(&mut doc, cs);
        let cs = clear_state(&doc, page, hd::HIGHLIGHTED_KEY);
        apply_raw(&mut doc, cs);
        assert!(!all(&doc, &after.elements, hd::HIGHLIGHTED_KEY));
        // Go to source: the bundle in its workspace; a control point leads to its path.
        assert_eq!(source_target(&doc, b), Some((ws, b)));
        let cp = crate::harness_paths::control_points(&doc, b)[0].id;
        assert_eq!(source_target(&doc, cp), Some((ws, b)));
    }
}
