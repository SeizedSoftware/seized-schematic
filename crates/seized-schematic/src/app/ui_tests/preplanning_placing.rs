//! From the pre-planning to the detailed planning (T14.22, ADR-0278): placing, assigning,
//! macros on pages, and Update detailed planning.

use super::*;
use crate::planning_place_ui::DetailedUpdate;
use crate::segment_nav_ui::NewSegment;
use crate::state::Dialog;
use seized_core::command::Change;
use seized_core::function::{Function, Representation};
use seized_core::identifier::Block;
use seized_core::object::{Object, ObjectId};
use seized_core::page::PageType;
use seized_core::planning as pl;
use seized_core::planning_place::Item;
use seized_core::segments::{self as sg, Basic};
use seized_core::symbol::VariantName;
use seized_core::value::Value;
use seized_geom::{Shape, pt};

fn segment(s: &mut AppState, parent: Option<ObjectId>, basic: Basic, d: &str) -> ObjectId {
    s.create_segment(&NewSegment {
        parent,
        definition: basic.builtin_name(),
        designation: d.into(),
    })
    .unwrap()
}

fn set(s: &mut AppState, id: ObjectId, key: &str, v: Value) {
    s.segment_system_step("t", vec![Change::set(id, key, v)])
        .unwrap();
}

fn text(s: &AppState, id: ObjectId, key: &str) -> String {
    let doc = &s.session().unwrap().doc;
    doc.get(id).unwrap().text(key).to_string()
}

fn linked(s: &AppState, segment: ObjectId) -> Vec<ObjectId> {
    pl::linked_functions(&s.session().unwrap().doc, segment)
}

/// The definition of the coil symbol of the IEC library.
fn coil(s: &AppState) -> String {
    let doc = &s.session().unwrap().doc;
    seized_core::project_symbols::find(doc, "IEC_Symbol", 14)
        .unwrap()
        .function
        .unwrap()
}

fn template(s: &mut AppState, segment: ObjectId) -> ObjectId {
    let coil = coil(s);
    let doc = &s.session().unwrap().doc;
    let (id, c) = seized_core::function_template::add(doc, segment, &coil).unwrap();
    s.segment_system_step("t", vec![c]).unwrap();
    id
}

/// The harness with a project, the structure segment "Hall" and the navigator open.
fn hall(dir: &std::path::Path) -> (Checked, ObjectId) {
    let mut h = harness(dir);
    let s = &mut h.state_mut().state;
    s.create_project(dir, "P").unwrap();
    let hall = segment(s, None, Basic::StructureSegment, "Hall");
    h.state_mut()
        .run("data.preplanning_navigator", &mut ActionContext::new());
    h.run_steps(4);
    (h, hall)
}

/// Writes variant `letter` of window macro `name`: a rectangle `width` wide, and shown as
/// representation type `r`.
fn write_macro(s: &AppState, name: &str, letter: char, r: Representation, width: f64) {
    use seized_core::macros::{Kind, Variant};
    let mut rect = Object::new(seized_core::props::class::GRAPHICAL_ELEMENT);
    rect.props.insert_raw(
        seized_core::graphics::GEOMETRY_KEY,
        0,
        Value::Shape(Shape::Rectangle {
            corner: pt(0.0, 0.0),
            width,
            height: 30.0,
            angle: 0.0,
        }),
    );
    let variant = Variant {
        representation: Some(r.code()),
        ..Variant::new(letter)
    };
    let file = seized_store::macro_file::path_of(&s.macros_dir, name, Kind::Window);
    seized_store::macro_file::save(
        &file,
        seized_store::macro_file::NewVariant {
            name,
            kind: Kind::Window,
            variant: &variant,
            elements: vec![rect],
            dts: &Default::default(),
            page: None,
            preview: None,
        },
        true,
    )
    .unwrap();
}

fn pages(s: &AppState) -> Vec<ObjectId> {
    let doc = &s.session().unwrap().doc;
    doc.of_class(seized_core::props::class::PAGE)
        .map(|p| p.id)
        .collect()
}

/// The left edges and widths of the rectangles on `page`.
fn rectangles(s: &AppState, page: ObjectId) -> Vec<(f64, f64)> {
    let doc = &s.session().unwrap().doc;
    let mut out: Vec<(f64, f64)> = doc
        .children(page)
        .filter(|o| o.class == seized_core::props::class::GRAPHICAL_ELEMENT)
        .filter_map(seized_core::graphics::shape_of)
        .map(|s| s.bounds())
        .map(|b| (b.min.x, b.width()))
        .collect();
    out.sort_by(|a, b| a.0.total_cmp(&b.0));
    out
}

fn click_in_dialog(h: &Checked, label: &str) {
    h.get_all_by_label(label).last().unwrap().click();
}

#[test]
fn templates_are_placed_in_a_representation_type_of_their_own() {
    // PRE-020: Place as, for one template alone, whatever the page's type; the function
    // hangs on the cursor, is linked and one undo takes it back.
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, hall) = hall(tmp.path());
    let s = &mut h.state_mut().state;
    let m = segment(s, Some(hall), Basic::PlanningObject, "M1");
    let first = template(s, m);
    template(s, m);
    let page = s
        .create_page("1", PageType::SchematicMultiLine, "", "", "")
        .unwrap();
    s.open_page(page);
    let item = Item {
        segment: m,
        part: Some(first),
    };
    s.place_preplanned(&[item], Some(Representation::SingleLine))
        .unwrap();
    s.pick_with(page, pt(60.0, 200.0), 1.0, false).unwrap();
    let placed = linked(s, m);
    assert_eq!(placed.len(), 1, "one template, one function");
    let doc = &s.session().unwrap().doc;
    let f = doc.get(placed[0]).unwrap();
    assert_eq!(f.parent, Some(page));
    assert_eq!(Function(f).representation(), Representation::SingleLine);
    // The selected component opens the segment (PRE-021), and Split takes the link away.
    s.element_selection.ids = [placed[0]].into();
    s.element_selection.page = Some(page);
    assert_eq!(s.selected_linked_segment(), Some(m));
    h.state_mut()
        .run("edit.linked_segment", &mut ActionContext::new());
    h.run_steps(2);
    let s = &mut h.state_mut().state;
    assert!(matches!(&s.dialog, Some(Dialog::Segment(_))));
    s.dialog = None;
    s.split_selection().unwrap();
    assert!(linked(s, m).is_empty());
}

#[test]
fn segments_are_assigned_one_click_each() {
    // PRE-021 acceptance: a planning object with a part assigned to a coil: the coil takes
    // the part and the link. Several hang on the cursor in turn; a structure segment is
    // refused by a component.
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, hall) = hall(tmp.path());
    let s = &mut h.state_mut().state;
    let page = s
        .create_page("1", PageType::SchematicMultiLine, "", "", "")
        .unwrap();
    s.open_page(page);
    let mut coils = Vec::new();
    for x in [60.0, 160.0] {
        let id = s
            .place_symbol(page, pt(x, 200.0), "IEC_Symbol", 14, VariantName::A)
            .unwrap();
        coils.push(id);
    }
    let mut objects = Vec::new();
    for d in ["K1", "K2"] {
        let m = segment(s, Some(hall), Basic::PlanningObject, d);
        let row = seized_core::part_reference::Row::new(&format!("PART.{d}"), "");
        let c = seized_core::part_reference::new_references(m, &[row]).unwrap();
        s.segment_system_step("part", c).unwrap();
        objects.push(m);
    }
    assert!(s.assign_segment(Item::segment(hall), coils[0]).is_err());
    s.start_assigning(objects.iter().copied().map(Item::segment).collect())
        .unwrap();
    assert!(s.pick_with(page, pt(110.0, 100.0), 1.0, false).is_err());
    for (n, x) in [60.0, 160.0].into_iter().enumerate() {
        assert!(s.assigning_text().unwrap().contains(["K1", "K2"][n]));
        s.pick_with(page, pt(x, 200.0), 2.0, false).unwrap();
        assert_eq!(linked(s, objects[n]), [coils[n]]);
        let rows = seized_core::part_reference::rows(&s.session().unwrap().doc, coils[n]);
        assert_eq!(rows[0].number, ["PART.K1", "PART.K2"][n]);
    }
    assert!(!s.tools.active.is_running(), "ends with the last");
    assert_eq!(s.assigning_text(), None);
    h.run_steps(2);
}

#[test]
fn planning_objects_dragged_into_the_page_navigator_make_pages() {
    // PRE-025 acceptance: with several macros per page, three objects dropped on the page
    // navigator stand side by side on one page. A macro of two representation types asks;
    // dropped on a page, it begins there.
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, hall) = hall(tmp.path());
    let s = &mut h.state_mut().state;
    write_macro(s, "Feeder", 'A', Representation::MultiLine, 50.0);
    let mut objects = Vec::new();
    for d in ["F1", "F2", "F3"] {
        let m = segment(s, Some(hall), Basic::PlanningObject, d);
        set(s, m, pl::MACRO_KEY, Value::Text("Feeder".into()));
        objects.push(m);
    }
    set(
        s,
        hall,
        sg::component_key(Block::LocationDesignation),
        Value::Text("O1".into()),
    );
    s.settings
        .set(pl::SEVERAL_MACROS_SETTING, Value::Bool(true))
        .unwrap();
    s.generate_from_macros(&objects, None).unwrap();
    let made = pages(s);
    assert_eq!(made.len(), 1);
    let at = rectangles(s, made[0]);
    assert_eq!(at.len(), 3);
    assert!(at.windows(2).all(|w| w[1].0 >= w[0].0 + 50.0), "{at:?}");
    let doc = &s.session().unwrap().doc;
    let page = doc.get(made[0]).unwrap();
    assert_eq!(page.text(Block::LocationDesignation.key()), "O1");
    assert_eq!(
        page.get(seized_core::planning_place::GENERATED_PAGE_KEY),
        Some(&Value::Bool(true))
    );
    // Dropped on that page: it still has room for one more.
    s.generate_from_macros(&objects[..1], Some(made[0]))
        .unwrap();
    assert_eq!(pages(s).len(), 1);
    assert_eq!(rectangles(s, made[0]).len(), 4);
    // Two representation types: the dialog asks, both chosen make two pages.
    write_macro(s, "Drive", 'A', Representation::MultiLine, 40.0);
    write_macro(s, "Drive", 'B', Representation::SingleLine, 40.0);
    let m = segment(s, Some(hall), Basic::PlanningObject, "M1");
    set(s, m, pl::MACRO_KEY, Value::Text("Drive".into()));
    s.generate_from_macros(&[m], None).unwrap();
    h.run_steps(3);
    h.get_by_role_and_label(egui::accesskit::Role::CheckBox, "Single-line")
        .click();
    h.run_steps(2);
    click_in_dialog(&h, "OK");
    h.run_steps(3);
    let s = &h.state().state;
    assert!(s.dialog.is_none());
    assert_eq!(pages(s).len(), 3);
    let doc = &s.session().unwrap().doc;
    let types: Vec<PageType> = pl::pages(doc, doc.get(m).unwrap())
        .into_iter()
        .map(|p| seized_core::page::PageRef(doc.get(p).unwrap()).page_type())
        .collect();
    assert_eq!(
        types,
        [PageType::SchematicMultiLine, PageType::SchematicSingleLine]
    );
}

#[test]
fn the_update_places_macros_again_on_protected_pages() {
    // PRE-024 "Place macros again", PRE-038 acceptance: generated pages refuse edits, and
    // the update, one undo step, still exchanges their macros. PRE-027: replacing parts is
    // confirmed first.
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, hall) = hall(tmp.path());
    let s = &mut h.state_mut().state;
    write_macro(s, "Feeder", 'A', Representation::MultiLine, 50.0);
    let m = segment(s, Some(hall), Basic::PlanningObject, "F1");
    set(s, m, pl::MACRO_KEY, Value::Text("Feeder".into()));
    s.settings
        .set(pl::PAGE_PROTECTION_SETTING, Value::Bool(true))
        .unwrap();
    s.generate_from_macros(&[m], None).unwrap();
    let page = pages(s)[0];
    let was = rectangles(s, page)[0];
    let refused = |s: &mut AppState| {
        let doc = &s.session().unwrap().doc;
        let element = doc.children(page).next().unwrap().id;
        let session = &mut s.project.as_mut().unwrap().session;
        session
            .commit("delete", vec![Change::Remove(element)])
            .is_err()
    };
    assert!(refused(s));
    write_macro(s, "Feeder", 'A', Representation::MultiLine, 80.0);
    s.dialog = Some(Dialog::UpdateDetailed(DetailedUpdate {
        segments: vec![hall],
        ..Default::default()
    }));
    h.run_steps(3);
    h.get_by_label("Place macros again").click();
    h.get_by_label("Synchronize parts").click();
    h.run_steps(2);
    click_in_dialog(&h, "OK");
    h.run_steps(3);
    assert_eq!(rectangles(&h.state().state, page)[0], was, "asks first");
    click_in_dialog(&h, "OK");
    h.run_steps(3);
    let s = &mut h.state_mut().state;
    assert!(s.dialog.is_none(), "{:?}", s.status);
    assert_eq!(rectangles(s, page), [(was.0, 80.0)], "where it was");
    assert!(refused(s), "protected again");
    s.project.as_mut().unwrap().session.undo().unwrap();
    assert_eq!(rectangles(s, page), [was]);
}

#[test]
fn renamed_locations_reach_the_placed_functions_on_update() {
    // PRE-024 acceptance, through the program.
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, hall) = hall(tmp.path());
    let s = &mut h.state_mut().state;
    let key = sg::component_key(Block::LocationDesignation);
    set(s, hall, key, Value::Text("O1".into()));
    let m = segment(s, Some(hall), Basic::PlanningObject, "M1");
    template(s, m);
    let page = s
        .create_page("1", PageType::SchematicMultiLine, "", "", "")
        .unwrap();
    s.open_page(page);
    s.place_preplanned(&[Item::segment(m)], None).unwrap();
    s.pick_with(page, pt(60.0, 200.0), 1.0, false).unwrap();
    let f = linked(s, m)[0];
    assert_eq!(text(s, f, Block::LocationDesignation.key()), "O1");
    set(s, hall, key, Value::Text("O2".into()));
    let o = seized_core::planning_update::Options {
        device_tags: true,
        ..Default::default()
    };
    s.update_detailed_planning(&[hall], &o).unwrap();
    assert_eq!(text(s, f, Block::LocationDesignation.key()), "O2");
}
