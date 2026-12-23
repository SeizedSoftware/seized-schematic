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
/// The colour permanently highlighted elements are drawn in: magenta.
pub const HIGHLIGHT_COLOR: u8 = 251;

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
                Some(o) if o.class == crate::harness_board_dims::SPIDER_CLASS => {
                    (98, "Spider diagrams", String::new())
                }
                Some(o) if o.class == crate::harness_board_bound::FAN_CLASS => {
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
    for e in own {
        groups.entry((102, "Drawn objects")).or_default().push(Row {
            source: None,
            label: e.class.clone(),
            elements: vec![e.id],
        });
    }
    groups
        .into_iter()
        .map(|((_, label), mut rows)| {
            rows.sort_by(|a, b| a.label.cmp(&b.label));
            Group { label, rows }
        })
        .collect()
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
/// them): a state is kept for a source when every one of its elements had it.
pub fn kept_states(doc: &Document, page: ObjectId) -> BTreeMap<ObjectId, Vec<&'static str>> {
    let mut by_source: BTreeMap<ObjectId, Vec<ObjectId>> = BTreeMap::new();
    for e in crate::graphics::elements(doc, page) {
        if let Some(s) = source_of(e) {
            by_source.entry(s).or_default().push(e.id);
        }
    }
    by_source
        .into_iter()
        .filter_map(|(s, es)| {
            let on: Vec<&'static str> = STATES.into_iter().filter(|k| all(doc, &es, k)).collect();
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
        apply_raw(&mut doc, hd::set_info(n, hd::REVISION_KEY, "B", 1));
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
