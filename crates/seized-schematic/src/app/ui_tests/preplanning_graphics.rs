//! Graphical pre-planning (T14.22, ADR-0279): segments travelling with copies and macros,
//! the Select structure window, boxes, lines and their cross-references.

use super::*;
use crate::segment_nav_ui::NewSegment;
use crate::state::Dialog;
use crate::tools::BoxKind;
use seized_core::command::Change;
use seized_core::object::ObjectId;
use seized_core::page::PageType;
use seized_core::segment_graphics as graphics;
use seized_core::segments::{self as sg, Basic};
use seized_core::value::Value;
use seized_geom::{Shape, pt};

fn project(dir: &std::path::Path, t: PageType) -> (Checked, ObjectId) {
    let mut h = harness(dir);
    let s = &mut h.state_mut().state;
    s.create_project(dir, "P").unwrap();
    let page = s.create_page("1", t, "", "", "").unwrap();
    s.open_page(page);
    h.run_steps(4);
    (h, page)
}

fn segment(s: &mut AppState, parent: Option<ObjectId>, basic: Basic, d: &str) -> ObjectId {
    s.create_segment(&NewSegment {
        parent,
        definition: basic.builtin_name(),
        designation: d.into(),
    })
    .unwrap()
}

fn rect(x: f64, y: f64, w: f64, h: f64) -> Shape {
    Shape::Rectangle {
        corner: pt(x, y),
        width: w,
        height: h,
        angle: 0.0,
    }
}

fn place(s: &mut AppState, id: ObjectId, page: ObjectId, shape: Shape) -> ObjectId {
    let before = placements(s, id);
    s.place_existing_box(page, id, shape).unwrap();
    placements(s, id)
        .into_iter()
        .find(|p| !before.contains(p))
        .unwrap()
}

fn placements(s: &AppState, id: ObjectId) -> Vec<ObjectId> {
    graphics::placements_of(&s.session().unwrap().doc, id)
        .iter()
        .map(|o| o.id)
        .collect()
}

fn select(s: &mut AppState, page: ObjectId, ids: &[ObjectId]) {
    s.element_selection.page = Some(page);
    s.element_selection.ids = ids.iter().copied().collect();
}

/// The designations below `parent`, sorted.
fn below(s: &AppState, parent: ObjectId) -> Vec<String> {
    let mut v: Vec<String> = sg::children(&s.session().unwrap().doc, parent)
        .iter()
        .map(|o| o.text(sg::DESIGNATION_KEY).to_string())
        .collect();
    v.sort();
    v
}

fn text(s: &AppState, id: ObjectId, key: &str) -> String {
    let doc = &s.session().unwrap().doc;
    doc.get(id).unwrap().text(key).to_string()
}

fn parent(s: &AppState, id: ObjectId) -> Option<ObjectId> {
    s.session().unwrap().doc.get(id).unwrap().parent
}

/// Saves the selection as variant `letter` of window macro `name`.
fn save(s: &mut AppState, name: &str, letter: char) -> std::path::PathBuf {
    s.ask_save_macro().unwrap();
    let Some(Dialog::SaveMacro(mut d)) = s.dialog.take() else {
        panic!("the save dialog");
    };
    d.name = name.into();
    d.letter = letter;
    s.save_macro(&d, true).unwrap();
    seized_store::macro_file::path_of(
        std::path::Path::new(d.dir.trim()),
        name,
        seized_core::macros::Kind::Window,
    )
}

fn click_last(h: &Checked, label: &str) {
    h.get_all_by_label(label).last().unwrap().click();
}

#[test]
fn a_copied_box_brings_a_segment_of_its_own() {
    // PRE-022: the copy of a box inside another box is a new segment there, with the next
    // number; the original stays.
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, page) = project(tmp.path(), PageType::PrePlanning);
    let s = &mut h.state_mut().state;
    let a = segment(s, None, Basic::StructureSegment, "A1");
    let m = segment(s, Some(a), Basic::PlanningObject, "M1");
    place(s, a, page, rect(10.0, 10.0, 200.0, 100.0));
    let p = place(s, m, page, rect(20.0, 20.0, 20.0, 20.0));
    select(s, page, &[p]);
    s.copy_elements(false).unwrap();
    s.place_clipboard(page, pt(50.0, 0.0)).unwrap();
    assert_eq!(below(s, a), ["M1", "M2"]);
    // Outside of the box it goes below the same superior.
    s.place_clipboard(page, pt(300.0, 0.0)).unwrap();
    assert_eq!(below(s, a), ["M1", "M2", "M3"]);
    s.undo(1).unwrap();
    assert_eq!(below(s, a), ["M1", "M2"]);
}

#[test]
fn moving_a_box_into_another_moves_its_segment() {
    // PRE-022: the hierarchy follows the nesting, a line's end its box (PRE-009).
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, page) = project(tmp.path(), PageType::PrePlanning);
    let s = &mut h.state_mut().state;
    let a = segment(s, None, Basic::StructureSegment, "A");
    let b = segment(s, None, Basic::StructureSegment, "B");
    place(s, a, page, rect(0.0, 0.0, 200.0, 200.0));
    let p = place(s, b, page, rect(300.0, 0.0, 40.0, 40.0));
    select(s, page, &[p]);
    s.transform_elements(
        page,
        &seized_geom::Transform::translate(pt(-280.0, 20.0)),
        false,
    )
    .unwrap();
    assert_eq!(parent(s, b), Some(a));
}

#[test]
fn a_box_is_a_polygon_too_and_the_definition_is_asked_when_several_fit() {
    // PRE-022: polygon symbols, and the choice of the definition.
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, page) = project(tmp.path(), PageType::PrePlanning);
    h.state_mut().run(
        "insert.structure_segment_polygon",
        &mut ActionContext::new(),
    );
    let s = &mut h.state_mut().state;
    for (x, y) in [(10.0, 10.0), (110.0, 10.0), (110.0, 60.0), (60.0, 90.0)] {
        s.pick_with(page, pt(x, y), 1.0, false).unwrap();
    }
    s.complete_tool().unwrap();
    assert!(matches!(s.dialog, Some(Dialog::Segment(_))), "made at once");
    s.dialog = None;
    let root = s.project.as_ref().unwrap().root;
    let first = sg::children(&s.session().unwrap().doc, root)[0].id;
    // A second definition of the kind: asked.
    let doc = &s.session().unwrap().doc;
    let mut d = seized_core::segment_definition::Definition::of(
        sg::definition(doc, &Basic::PlanningObject.builtin_name()).unwrap(),
    );
    d.name = "my.pump".into();
    let changes = sg::import(doc, root, vec![d], false);
    s.segment_system_step("t", changes).unwrap();
    // Imported ones come "not to be used anymore" (PRE-006).
    let pump = sg::definition(&s.session().unwrap().doc, "my.pump")
        .unwrap()
        .id;
    s.segment_system_step(
        "t",
        vec![Change::set(pump, sg::DO_NOT_USE_KEY, Value::Bool(false))],
    )
    .unwrap();
    s.insert_box(
        page,
        BoxKind::PrePlanningObject,
        rect(30.0, 20.0, 20.0, 20.0),
    )
    .unwrap();
    assert!(s.drawn_segment.is_some());
    h.run_steps(4);
    assert!(h.query_by_label("Select a segment definition").is_some());
    h.state_mut().state.drawn_segment.as_mut().unwrap().1 = "my.pump".into();
    h.run_steps(2);
    click_last(&h, "OK");
    h.run_steps(4);
    let doc = &h.state().state.session().unwrap().doc;
    let made = sg::children(doc, first);
    assert_eq!(made.len(), 1);
    assert_eq!(made[0].text(sg::DEFINITION_KEY), "my.pump");
}

#[test]
fn an_existing_connection_object_is_placed_as_a_line() {
    // PRE-022: Place on a cable planning object attaches a polyline and sets its ends.
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, page) = project(tmp.path(), PageType::PrePlanning);
    let s = &mut h.state_mut().state;
    let a = segment(s, None, Basic::StructureSegment, "A");
    let m = segment(s, Some(a), Basic::PlanningObject, "M1");
    let n = segment(s, Some(a), Basic::PlanningObject, "M2");
    let w = segment(s, Some(a), Basic::CablePlanningObject, "W1");
    place(s, m, page, rect(10.0, 10.0, 20.0, 20.0));
    place(s, n, page, rect(100.0, 10.0, 20.0, 20.0));
    s.start_segment_box(w).unwrap();
    for x in [20.0, 60.0, 110.0] {
        s.pick_with(page, pt(x, 20.0), 1.0, false).unwrap();
    }
    assert_eq!(placements(s, w).len(), 1);
    let o = s.session().unwrap().doc.get(w).unwrap();
    assert_eq!(graphics::end_of(o, graphics::SOURCE_KEY), Some(m));
    assert_eq!(graphics::end_of(o, graphics::TARGET_KEY), Some(n));
}

#[test]
fn a_deleted_box_keeps_its_segment_until_nothing_below_is_placed() {
    // PRE-022: the box with a placed subordinate goes silently; without one the segment's
    // deletion is offered. The next placement becomes the first.
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, page) = project(tmp.path(), PageType::PrePlanning);
    let s = &mut h.state_mut().state;
    let a = segment(s, None, Basic::StructureSegment, "A");
    let m = segment(s, Some(a), Basic::PlanningObject, "M1");
    let pa = place(s, a, page, rect(10.0, 10.0, 100.0, 100.0));
    let first = place(s, m, page, rect(20.0, 20.0, 20.0, 20.0));
    let second = place(s, m, page, rect(200.0, 20.0, 20.0, 20.0));
    select(s, page, &[pa]);
    s.delete_elements().unwrap();
    assert!(s.unplaced_segments.is_none(), "M1 is still placed");
    select(s, page, &[first]);
    s.delete_elements().unwrap();
    assert!(s.unplaced_segments.is_none());
    let doc = &s.session().unwrap().doc;
    assert!(graphics::is_main(doc.get(second).unwrap()));
    select(s, page, &[second]);
    s.delete_elements().unwrap();
    h.run_steps(4);
    assert!(h.query_by_label("Delete segments").is_some());
    click_last(&h, "Delete");
    h.run_steps(4);
    let s = &h.state().state;
    assert!(s.session().unwrap().doc.get(m).is_none());
    assert!(s.session().unwrap().doc.get(a).is_some());
}

/// A P&I page with loops "T1", "T2" of structure segment "A" placed and saved: as variant A
/// with both, as variant B with the first only.
fn loops(s: &mut AppState, page: ObjectId) -> (std::path::PathBuf, ObjectId, [ObjectId; 2]) {
    let a = segment(s, None, Basic::StructureSegment, "A");
    let one = segment(s, Some(a), Basic::PctLoop, "T 1");
    let two = segment(s, Some(a), Basic::PctLoop, "T 2");
    use seized_core::pct;
    for (id, n) in [(one, "1"), (two, "2")] {
        let v = |t: &str| Value::Text(t.into());
        s.segment_system_step(
            "t",
            vec![
                Change::set(id, pct::MEASURAND_KEY, v("T")),
                Change::set(id, pct::NUMBER_KEY, v(n)),
            ],
        )
        .unwrap();
    }
    let p = place(s, one, page, rect(10.0, 10.0, 10.0, 10.0));
    let q = place(s, two, page, rect(40.0, 10.0, 10.0, 10.0));
    select(s, page, &[p, q]);
    let file = save(s, "loops", 'A');
    select(s, page, &[p]);
    save(s, "loops", 'B');
    (file, a, [one, two])
}

#[test]
fn loops_of_a_macro_are_sorted_in_the_select_structure_window() {
    // PRE-054, PRE-056: on a P&I page the window opens; one loop is assigned to an existing
    // one, the other inserted below a structure segment.
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, page) = project(tmp.path(), PageType::ProcessInstrumentation);
    let s = &mut h.state_mut().state;
    let (file, _, [one, _]) = loops(s, page);
    let b = segment(s, None, Basic::StructureSegment, "B");
    let there = segment(s, Some(b), Basic::PctLoop, "T 7");
    s.insert_macro(&file, 'A').unwrap();
    let box_of = placements(s, one)[0];
    assert_eq!(s.element_tooltip(box_of).as_deref(), Some("A T 1"));
    s.place_clipboard(page, pt(100.0, 100.0)).unwrap();
    assert!(placements(s, there).is_empty(), "asked first");
    let d = s.structure_sort.as_mut().unwrap();
    let id = |d: &crate::structure_sort_ui::StructureSort, name: &str| {
        d.objects
            .iter()
            .find(|o| o.class == sg::CLASS && o.text(sg::DESIGNATION_KEY) == name)
            .unwrap()
            .id
    };
    // Start over: nothing sorted.
    d.to.clear();
    let (one, two) = (id(d, "T 1"), id(d, "T 2"));
    d.select(one, false);
    d.target = Some(there);
    h.run_steps(4);
    click_last(&h, "Assign");
    h.run_steps(4);
    click_last(&h, "OK");
    h.run_steps(4);
    let s = &mut h.state_mut().state;
    let d = s.structure_sort.as_mut().unwrap();
    assert!(d.error.as_ref().unwrap().contains("T 2"), "one is missing");
    d.select(two, false);
    d.target = Some(b);
    h.run_steps(4);
    click_last(&h, "Insert");
    h.run_steps(4);
    click_last(&h, "OK");
    h.run_steps(4);
    let s = &h.state().state;
    assert!(s.structure_sort.is_none(), "{:?}", s.structure_sort);
    assert_eq!(placements(s, there).len(), 1);
    assert_eq!(below(s, b).len(), 2);
}

#[test]
fn undo_takes_a_sorted_segment_back_with_its_structure() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, page) = project(tmp.path(), PageType::ProcessInstrumentation);
    let s = &mut h.state_mut().state;
    let (file, a, [one, _]) = loops(s, page);
    s.insert_macro(&file, 'A').unwrap();
    s.place_clipboard(page, pt(100.0, 100.0)).unwrap();
    let mut d = s.structure_sort.take().unwrap();
    let doc = &s.session().unwrap().doc;
    let top = seized_core::segment_tree::tops(&d.objects)[0].id;
    let child = d
        .objects
        .iter()
        .find(|o| o.text(sg::DESIGNATION_KEY) == "T 1")
        .unwrap()
        .id;
    d.select(top, false);
    d.target = Some(a);
    d.insert(doc).unwrap();
    assert!(d.unsorted().is_empty(), "the full structure went along");
    d.select(child, false);
    d.undo().unwrap();
    assert_eq!(d.unsorted().len(), 2, "back with its superior structure");
    d.select(top, false);
    d.select(child, true);
    assert!(d.insert(doc).is_err(), "a segment and one below it");
    // Only the same basic definition is assigned; whole structures match.
    d.select(child, false);
    assert!(d.assign(doc).is_err());
    d.select(top, false);
    d.assign(doc).unwrap();
    assert!(d.is_assigned(child));
    d.assign(doc).unwrap();
    assert_eq!(d.unsorted().len(), 2, "pressed again");
    let _ = one;
}

#[test]
fn a_page_with_a_structure_segment_takes_the_loops_without_asking() {
    // PRE-043: the page property says where inserted loops go; it is chosen from the
    // project's structure segments.
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, page) = project(tmp.path(), PageType::ProcessInstrumentation);
    let s = &mut h.state_mut().state;
    let (file, _, _) = loops(s, page);
    let b = segment(s, None, Basic::StructureSegment, "B");
    let choices = s.structure_segment_choices();
    let names: Vec<&str> = choices.iter().map(|(_, n)| n.as_str()).collect();
    assert_eq!(names, ["-", "A", "B"]);
    s.project
        .as_mut()
        .unwrap()
        .session
        .commit(
            "t",
            vec![Change::set(
                page,
                graphics::PAGE_SEGMENT_KEY,
                choices[2].0.clone(),
            )],
        )
        .unwrap();
    s.insert_macro(&file, 'A').unwrap();
    s.place_clipboard(page, pt(100.0, 100.0)).unwrap();
    assert!(s.structure_sort.is_none());
    // PRE-040: loop numbers are unique in the project unless a tree level says otherwise.
    assert_eq!(below(s, b), ["T 3", "T 4"]);
}

#[test]
fn an_exchanged_variant_keeps_its_loops() {
    // PRE-054: to the variant with fewer loops: the first keeps its segment, the other is
    // offered for deletion; back again the added loop is asked about.
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, page) = project(tmp.path(), PageType::ProcessInstrumentation);
    let s = &mut h.state_mut().state;
    let (file, _, _) = loops(s, page);
    let b = segment(s, None, Basic::StructureSegment, "B");
    s.insert_macro(&file, 'A').unwrap();
    s.place_clipboard(page, pt(100.0, 100.0)).unwrap();
    let mut d = s.structure_sort.take().unwrap();
    for (n, name) in ["T 1", "T 2"].into_iter().enumerate() {
        let id = d
            .objects
            .iter()
            .find(|o| o.text(sg::DESIGNATION_KEY) == name)
            .unwrap()
            .id;
        d.select(id, n > 0);
    }
    d.target = Some(b);
    d.to.clear();
    d.insert(&s.session().unwrap().doc).unwrap();
    s.sort_structure(&d).unwrap();
    let mut made: Vec<ObjectId> = sg::children(&s.session().unwrap().doc, b)
        .iter()
        .map(|o| o.id)
        .collect();
    made.sort_by_key(|id| text(s, *id, seized_core::pct::NUMBER_KEY));
    assert_eq!(made.len(), 2);
    let element = placements(s, made[0])[0];
    s.replace_placed_macro(element, Some('B')).unwrap();
    assert!(s.structure_sort.is_none());
    assert_eq!(placements(s, made[0]).len(), 1, "it kept its segment");
    let rows = s.planning_deletion.take().unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].segment, made[1]);
    let element = placements(s, made[0])[0];
    s.replace_placed_macro(element, Some('A')).unwrap();
    let d = s.structure_sort.take().expect("asked about the added loop");
    assert!(d.unsorted().is_empty(), "with a proposal");
    s.sort_structure(&d).unwrap();
    assert_eq!(placements(s, made[0]).len(), 1);
    assert_eq!(sg::children(&s.session().unwrap().doc, b).len(), 3);
}

#[test]
fn a_segment_places_its_graphical_macro() {
    // PRE-029: dropped on a pre-planning page the macro's top segment is the dropped one,
    // its subordinates missing in the project are made.
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, page) = project(tmp.path(), PageType::PrePlanning);
    let s = &mut h.state_mut().state;
    let a = segment(s, None, Basic::StructureSegment, "A");
    let m = segment(s, Some(a), Basic::PlanningObject, "M1");
    let p = place(s, a, page, rect(10.0, 10.0, 100.0, 100.0));
    let q = place(s, m, page, rect(20.0, 20.0, 20.0, 20.0));
    select(s, page, &[p, q]);
    let file = save(s, "unit", 'A');
    let b = segment(s, None, Basic::StructureSegment, "B");
    let name = s.macro_name(&file);
    s.segment_system_step(
        "t",
        vec![Change::set(b, sg::GRAPHICAL_MACRO_KEY, Value::Text(name))],
    )
    .unwrap();
    s.drop_preplanned(&[seized_core::planning_place::Item {
        segment: b,
        part: None,
    }])
    .unwrap();
    s.place_clipboard(page, pt(200.0, 0.0)).unwrap();
    assert!(
        s.structure_sort.is_none(),
        "not asked on pre-planning pages"
    );
    assert_eq!(placements(s, b).len(), 1);
    assert_eq!(below(s, b), ["M1"]);
    // Its field is on the dialog's first tab.
    s.open_segment(b);
    h.run_steps(4);
    assert!(
        h.query_by_label("Macro for pre-planning and P&I diagram")
            .is_some()
    );
}

#[test]
fn pages_bring_their_segments_along() {
    // PRE-022: a copied page is graphical planning of its own.
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, page) = project(tmp.path(), PageType::PrePlanning);
    let s = &mut h.state_mut().state;
    let a = segment(s, None, Basic::StructureSegment, "A1");
    let m = segment(s, Some(a), Basic::PlanningObject, "M1");
    place(s, a, page, rect(10.0, 10.0, 100.0, 100.0));
    place(s, m, page, rect(20.0, 20.0, 20.0, 20.0));
    let p = s.project.as_ref().unwrap();
    let copies = seized_core::page_copy::copy_pages(
        &p.session.doc,
        &[page],
        &s.page_structure,
        &s.completion(),
    );
    let stored = seized_core::macros::page_elements(&copies, "m", "");
    let read = seized_core::macros::page_copies(&stored);
    assert_eq!(read[0].segments.len(), copies[0].segments.len());
    assert!(copies[0].segments.len() >= 2);
    let row = seized_core::page_copy::CopyRow {
        source_structure: Vec::new(),
        source_name: "1".into(),
        source_description: String::new(),
        structure: Vec::new(),
        name: "2".into(),
        description: String::new(),
    };
    let (user, lang) = ("x".to_string(), s.lang.clone());
    let (_, changes, _) = seized_core::page_copy::paste_pages(
        &p.session.doc,
        p.root,
        &read,
        &[row],
        false,
        &s.page_structure,
        seized_core::page_copy::Stamp {
            creator: &user,
            now: 0,
            lang: &lang,
        },
    )
    .unwrap();
    let changes = seized_core::segment_carry::paste(
        &p.session.doc,
        &read,
        changes,
        &seized_core::pct::Numbering::from_settings(&s.settings),
    )
    .unwrap();
    let root = p.root;
    s.segment_system_step("Paste", changes).unwrap();
    assert_eq!(below(s, root), ["A1", "A2"]);
}

#[test]
fn boxes_refer_to_each_other_and_the_counterpiece_follows() {
    // PRE-023: the prefix of the page type, the display table, and Go to (counterpiece).
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, page) = project(tmp.path(), PageType::PrePlanning);
    let s = &mut h.state_mut().state;
    let a = segment(s, None, Basic::StructureSegment, "A");
    let first = place(s, a, page, rect(10.0, 10.0, 100.0, 100.0));
    let pid = s
        .create_page("2", PageType::ProcessInstrumentation, "", "", "")
        .unwrap();
    s.open_page(pid);
    let second = place(s, a, pid, rect(10.0, 10.0, 100.0, 100.0));
    s.settings
        .set(
            seized_core::xref::PREFIX_SETTINGS[4].1,
            Value::Text("PI ".into()),
        )
        .unwrap();
    let refs = |s: &AppState, id: ObjectId| -> Vec<String> {
        let doc = &s.session().unwrap().doc;
        graphics::references(
            doc,
            doc.get(id).unwrap(),
            &seized_core::xref::Settings::from_settings(&s.settings),
            &s.page_structure,
        )
        .into_iter()
        .map(|(_, t)| t)
        .collect()
    };
    let shown = refs(s, first);
    assert_eq!(shown.len(), 1);
    assert!(shown[0].starts_with("PI "), "{shown:?}");
    s.go_to_counterpiece(second).unwrap();
    assert_eq!(s.selected_page, Some(page));
    s.settings
        .set(seized_core::xref::PANDI_SETTING, Value::Bool(false))
        .unwrap();
    assert!(refs(s, first).is_empty());
}

#[test]
fn a_loop_is_placed_with_a_symbol_and_its_type_follows_the_symbol_data() {
    // PRE-044 acceptance: PLC / control room gives the matrix cell's symbol. From the symbol
    // selection: a new loop below the chosen structure segment, which stays on the cursor;
    // its type then changes with the symbol only.
    use crate::state::Dialog;
    use seized_core::pct::{self, Implementation, Site};
    let tmp = tempfile::tempdir().unwrap();
    let mut s = crate::actions::tests::test_state(tmp.path());
    s.create_project(tmp.path(), "P").unwrap();
    let kind = seized_core::PageType::ProcessInstrumentation;
    let page = s.create_page("1", kind, "", "", "").unwrap();
    s.open_page(page);
    let area = s
        .create_segment(&crate::segment_nav_ui::NewSegment {
            parent: None,
            definition: Basic::StructureSegment.builtin_name(),
            designation: "A1".into(),
        })
        .unwrap();
    let library = seized_core::symbol_starter::PCT_NAME;
    let have = {
        let doc = &s.session().unwrap().doc;
        seized_core::project_symbols::libraries(doc)
            .iter()
            .any(|l| l.name == library)
    };
    if !have {
        let root = s.project.as_ref().unwrap().root;
        let doc = &s.session().unwrap().doc;
        let lib = seized_core::symbol_starter::pct_library();
        let (_, changes) = seized_core::project_symbols::add(doc, root, &lib).unwrap();
        s.segment_system_step("library", changes).unwrap();
    }
    let t = (Implementation::Plc, Site::ControlRoom);
    let number = pct::symbol_number(t);
    s.start_placing(
        library.into(),
        number,
        seized_core::symbol::VariantName::A,
        Vec::new(),
    )
    .unwrap();
    assert!(s.loop_symbols_dialog().is_some_and(|d| d.loops));
    let pt = seized_geom::Point::new;
    s.pick_with(page, pt(50.0, 50.0), 1.0, false).unwrap();
    s.pick_with(page, pt(60.0, 60.0), 1.0, false).unwrap();
    // No structure segment is set at the page: it is asked for.
    let (d, definition) = s.drawn_segment.take().unwrap();
    assert_eq!(d.parent, Some(area));
    s.insert_drawn(d, &definition).unwrap();
    let Some(Dialog::Segment(mut d)) = s.dialog.take() else {
        panic!("the loop's properties");
    };
    let id = d.id;
    let doc = &s.session().unwrap().doc;
    assert_eq!(doc.get(id).unwrap().parent, Some(area));
    assert_eq!(pct::pct_type(doc.get(id).unwrap()), t);
    assert!(crate::loop_symbol_ui::type_is_fixed(
        doc,
        doc.get(id).unwrap()
    ));
    assert_eq!(d.symbol_library.as_deref(), Some(library));
    // Another symbol of the library gives the loop its type.
    let other = crate::loop_symbol_ui::project_symbols(doc)
        .into_iter()
        .find(|x| x.2 == 1)
        .unwrap();
    crate::loop_symbol_ui::choose(&s, &mut d, other.0);
    s.apply_segment(&mut d).unwrap();
    let doc = &s.session().unwrap().doc;
    assert_eq!(
        pct::pct_type(doc.get(id).unwrap()),
        (Implementation::General, Site::OnSite)
    );
    // It is still on the cursor.
    s.pick_with(page, pt(80.0, 50.0), 1.0, false).unwrap();
    s.pick_with(page, pt(90.0, 60.0), 1.0, false).unwrap();
    let doc = &s.session().unwrap().doc;
    assert_eq!(
        seized_core::segment_graphics::placements_of(doc, id).len(),
        2
    );
    // NEWS-026: drawn from the half-size library its texts are on a layer of their own.
    let first = seized_core::segment_graphics::placements_of(doc, id)[0].id;
    let half = seized_core::symbol_starter::PCT_HALF_NAME;
    let c = Change::set(first, pct::LIBRARY_KEY, Value::Text(half.into()));
    s.segment_system_step("half", vec![c]).unwrap();
    let items = s.page_content(page).unwrap().items.clone();
    let layer_of_texts = |of: ObjectId| -> Vec<i64> {
        items
            .iter()
            .filter(|it| it.id == of && it.text.is_some())
            .map(|it| it.layer)
            .collect()
    };
    let texts = layer_of_texts(first);
    let own = seized_core::layers::PCT_LOOP_HALF_TEXTS;
    assert!(!texts.is_empty() && texts.iter().all(|l| *l == own));
}

#[test]
fn segments_left_without_a_placement_are_listed_as_a_tree_with_further_columns() {
    // PRE-054: definition and description on demand; "None" keeps a segment.
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, page) = project(tmp.path(), PageType::ProcessInstrumentation);
    let s = &mut h.state_mut().state;
    let (_, a, [one, two]) = loops(s, page);
    let placed: Vec<ObjectId> = [one, two]
        .iter()
        .flat_map(|id| placements(s, *id))
        .collect();
    let removed = placed.into_iter().map(Change::Remove).collect();
    s.segment_system_step("gone", removed).unwrap();
    let doc = &s.session().unwrap().doc;
    let rows = graphics::superfluous(doc, &[two, one, a]);
    assert_eq!(
        rows.iter()
            .map(|r| (r.segment, r.depth))
            .collect::<Vec<_>>(),
        [(a, 0), (one, 1), (two, 1)]
    );
    s.planning_deletion = Some(rows);
    h.run_steps(4);
    let title = "Segment definition";
    assert_eq!(h.query_all_by_label(title).count(), 0);
    click_last(&h, "Configure representation");
    h.run_steps(4);
    click_last(&h, title);
    h.run_steps(4);
    assert_eq!(h.query_all_by_label(title).count(), 1, "the column's title");
    let s = &mut h.state_mut().state;
    for r in s.planning_deletion.as_mut().unwrap() {
        r.delete = r.segment == two;
    }
    h.run_steps(2);
    click_last(&h, "OK");
    h.run_steps(4);
    let doc = &h.state().state.session().unwrap().doc;
    assert!(doc.get(one).is_some() && doc.get(two).is_none());
}
